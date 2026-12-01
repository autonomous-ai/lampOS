# Bảng A/B vòng lặp lõi

Mở `core-loop.html` từ scorecard. R0 tắt vòng lặp, R bật vòng lặp; hai nhánh dùng
cùng build đã xác minh. Nhóm integration dùng bản tích hợp có đo đạc,
**không phải stable đang cài**. Nhóm installed dùng release đã cài có chứng nhận
khả năng R0/R và cấu hình thử nghiệm, không phải cấu hình xuất xưởng nguyên trạng.
Bộ chọn và phần mô tả phân biệt hai chế độ; không gộp chúng. Không kết nối đèn,
gọi mô hình hay thu thập qua mạng. [English](CORE_LOOP.md).

## Nhập báo cáo cục bộ

Trang tĩnh ở cổng 8766 không đọc thư mục bất kỳ. Đặt `manifest.json` cạnh báo cáo
`interleave.py` đã lưu từ #9199. Đường dẫn và đích symlink phải nằm trong thư mục
đó. Lấy hash bằng `shasum -a 256 REPORT.json`.

```json
{
  "version": "core-loop-scoreboard-input/1",
  "reports": [{
    "file": "interleaved-SESSION.json",
    "sha256": "REPLACE_WITH_ACTUAL_64_CHARACTER_SHA256",
    "night": "2026-12-01",
    "lamp": "lamp-dbda"
  }],
  "reviews": []
}
```

Thay hash mẫu bằng SHA-256 thật dài 64 ký tự. `night` là ngày địa phương lúc bắt
đầu phiên, kể cả phiên qua nửa đêm, không phải ngày nhập. Từ thư mục
`lampOS/tools/fleet-health`:

```sh
node import_core_loop.mjs /path/to/reports/manifest.json data/local/core-loop-scoreboard.json
node --test test_core_loop.mjs
```

Thư mục đầu ra phải có sẵn. Sau nhập bấm Refresh reports, không cần khởi động lại
máy chủ. Nhập lỗi giữ file trước; tải trình duyệt lỗi giữ dữ liệu đang xem. Thời
hạn tải là 5 giây. Không có lịch thu thập tự động. Tối đa 1.000 báo cáo, 20 MiB/file.

Không phục vụ báo cáo gốc qua web. Công cụ chỉ chuyển số đếm, thời lượng suy ra,
khóa cảnh/lần thử tổng hợp, hash, trạng thái đóng, ngày và bí danh đèn. Loại nội
dung, tên, ID yêu cầu/boot của thiết bị, dấu giọng và bản ghi. Kiểm tra hash;
hash trùng chỉ tính một lần, metadata mâu thuẫn hoặc nội dung trùng được định
dạng lại bị từ chối. Đầu vào có dấu `synthetic`, `not_field_evidence` hoặc
`synthetic_fixture` của producer installed bị từ chối khi trường tồn tại, kể cả
giá trị false hoặc null. Không đưa
số đo mẫu vào thư mục dữ liệu.

## Hợp đồng đo

| Hàng | Nguồn |
|---|---|
| Calls answered | `answered` trực tiếp / cơ hội chấm cảnh A. |
| Questions answered | `answered` trực tiếp / B `question`, C và E. Loại lời gọi không chấm, B legacy và lời mở đầu C. |
| Side lines held | Chưa có: snapshot bỏ D. Không lấy phần bù câu trả lời phòng làm số câu bị giữ. |
| Lines spoken over the lamp's answer | Chưa có: dữ liệu là đèn nói đè người, ngược chiều cần đo. |
| Added delay p50 / p90 | `final_to_request_ms` = `request_ns − final_ns`, trên lần thử ghép tin cậy. Xử lý cục bộ, không phải độ trễ âm thanh. |
| Grant time p50 / p90 | `ask_to_grant_ms` của R = `grant_ns − ask_ns`, sau ghép policy. R0 chỉ không áp dụng khi có bản ghi off/not-applicable hợp lệ; thiếu bản ghi thì Not measured. Cả hai đều không phải số 0 đo được. |

Kết quả muộn, giữ, không nghe và chưa rõ được giữ riêng. Thu thập thiếu thì
không nghe cũng tính là chưa rõ; không chứng minh đã giữ. Trả lời trực tiếp
không chứng minh trả lời đúng. Hàng thiếu ghi Not measured. Khoảng trống thu thập
và cờ suy giảm mô tả vẫn hiển thị cạnh kết luận.

Chỉ phiên hoàn tất, kiểm tra build hợp lệ, một manifest, trạng thái off/on quan
sát được, khối baseline/new liền nhau và cơ hội duy nhất khớp theo thứ tự mới
đóng góp cặp. Phiên lỗi, đang chạy, chưa xác minh hay không khớp bị loại khỏi
tổng và đếm riêng. SHA-256 nguồn và trạng thái vẫn hiển thị. Ghép thời gian theo
cặp + cảnh/chỉ số/role/chỉ số lượt/lần thử, không theo ID đèn. Lần thiếu, không
tin cậy và lỗi toàn vẹn vẫn là chưa rõ.

Với báo cáo integration, bắt buộc có bằng chứng khôi phục sản phẩm đã cài ở cuối phiên, kiểm tra riêng
với bằng chứng các nhánh tích hợp. Schema khôi phục không có hash manifest:
kiểm tra phase/arm, dấu khôi phục, định danh build khớp, hash staged và bằng chứng
binary đang chạy từ bản đã cài. Thiếu hoặc bị từ chối khôi phục sẽ loại phiên;
không bỏ bằng chứng để làm phiên đạt.

Báo cáo installed R0/R dùng `builds.installed_pair`: đúng schema
`installed-core-loop-build/1`, sequence/commit khớp `builds.installed`, bốn
SHA-256 voice/policy/skills/world và capability `core-loop-r0-r/1`.
Từ chối định danh trộn integration/installed/candidate. Mọi khối và bằng chứng
phải giữ nguyên chứng nhận và hash manifest.

Kiểm tra bằng chứng installed theo thứ tự khối: `before_transition`,
`before_playback`, `before_diagnostics` nếu khối có diagnostics, rồi
`after_block`. Bắt đầu với trạng thái quan sát `initial`, luân phiên R0/R,
kết thúc bằng đúng một `after_restore` có dấu
`initial_installed_configuration_and_world_state`. `measurement_failure` và
`restoration_failure` đều phải có giá trị null rõ ràng. Thiếu bằng chứng, bị từ
chối hoặc lỗi dọn dẹp sẽ loại toàn phiên.
Khôi phục thành công riêng lẻ không ghi đè được lỗi dọn dẹp.

Yêu cầu khóa updater, hash boot/controller/show ổn định, hash đã cài của cả năm
tiến trình gồm lamp-name, định danh và thời điểm bắt đầu hợp lệ, cờ đúng nhánh,
và quan sát `core-loop-show/1` khớp từ script show đã ghim (`c62258cd…`). Mỗi quan
sát kiểm tra tiến trình/show của chính nó; producer không chứng minh PID liên
tục suốt khối phát. Bằng chứng đầu/cuối phải khớp cờ ban đầu và
trạng thái active của world; tiến trình khôi phục được phép đổi PID/start time.
Producer xác minh cấu hình unit gốc, drop-in sở hữu, hash đường dẫn đã phân giải
và việc nhả khóa cuối, nhưng không xuất bằng chứng độc lập cho các phần đó:
importer dựa vào trạng thái verified và dọn dẹp thành công rõ ràng của producer.
Đây là kiểm tra tính nhất quán bằng chứng đã lưu, không phải chứng nhận mật mã.

Định danh nhóm installed còn giữ hash mô hình tên, cờ được bảo toàn
`LAMP_ENDPOINT_CALLED_QUESTION`, hash controller/show để không gộp các cấu hình
khác nhau. Chỉ nhãn `build_mode` thuộc tập giá trị đóng và hash nhóm được đưa ra
trình duyệt; chi tiết tiến trình/cấu hình không vào dữ liệu phục vụ. File
scoreboard cũ thiếu nhãn này vẫn được xem là nhóm integration.

Chọn đèn/bộ build rồi chọn một đêm hoặc mọi đêm. Tổng gộp số đếm và mẫu thời gian,
không lấy trung bình phân vị từng đêm hay trộn đèn/build. Phân vị nội suy tuyến
tính. Không coi số câu là thử nghiệm độc lập; không tuyên bố khoảng tin cậy hoặc
đã nghiệm thu.

## Kết luận Tests

Pilot một đêm/hai cặp chưa có enum bốn mức và trả INCONCLUSIVE. Mặc định
**not yet sure**. Không suy kết luận từ `comparison.keep`, dấu chênh lệch thuận
lợi hay số bằng nhau. “Same” cần bằng chứng tương đương mà kit chưa hỗ trợ.

Có thể chép kết luận Tests thật sau này vào `reviews`:

```json
{
  "by": "Tests",
  "reports": ["EXACT_REPORT_SHA256"],
  "source": "https://github.com/autonomous-ai/lampOS/issues/9199#issuecomment-123",
  "verdicts": {"calls": "better"}
}
```

Đây là ghi nguồn, không phải chữ ký; người nhập phải kiểm tra bình luận. Các
khóa: `calls`, `questions`, `side_lines`, `over_answer`, `delay_p50`, `delay_p90`,
`grant_p50`, `grant_p90`. Giá trị: `better`, `same`, `worse`, `not yet sure`.
Tập hash phải khớp chính xác báo cáo đang chọn. Kết luận mâu thuẫn giữ chưa chắc;
hàng chưa có dữ liệu không nhận kết luận tốt. Tổng mọi đêm cần kết luận riêng
cho toàn tập, không gộp kết luận từng đêm.
Quy tắc này áp dụng cho mọi hàng: thời gian không có mẫu hoặc số đếm hoàn toàn
chưa rõ vẫn chưa chắc dù kết luận khớp hash. So sánh grant còn cần bằng chứng
đường R0 thực sự không áp dụng. Link kết luận không áp dụng vẫn hiển thị riêng.

## Kiểm tra

Test Node kiểm tra bằng chứng, ghép cặp, thiếu dữ liệu, trùng nhập, thời gian,
lọc riêng tư, nguồn kết luận, tách cohort và phân vị gộp. Mục tiêu tính toán trên
máy chủ dưới 2 giây cho 100 lần tổng hợp 100 đêm (dưới 20 ms/lần), không thay thế
đo thời gian vẽ trình duyệt hoặc độ trễ đèn. Không cần truy cập đèn. Cần thử nhập
báo cáo thật khi #9199 cung cấp. Trang này không thay đổi sản phẩm hay thiết bị.

`fixtures/core-loop-producer-synthetic.json` được trích từ probe của Tests ở
bình luận #9291 số 7311492738; SHA-256 nguồn là
`bb5c3390c601212ce47cf4698af616a72b5ff3fb20950365ed4a6d083015ab51`.
Probe chạy phương thức producer thật với I/O thiết bị/subprocess được giả lập.
Giữ nguyên build checks và trường khối được đọc, bỏ tổng hợp không dùng.
Fixture đánh dấu synthetic/not-field-evidence và bị công cụ nhập thật từ chối.
Test bao phủ khôi phục hai cặp thành công, thiếu/lỗi khôi phục, thiếu một phần
hoặc toàn bộ đồng hồ R0, và kết luận không áp dụng khi không có mẫu qua mã trang.

`fixtures/core-loop-installed-synthetic.json` giữ các trường khối được đọc và
toàn bộ chuỗi bằng chứng từ fixture chạy phương thức thật của Tests cho chế độ
installed, #9199 bình luận 7318933329; SHA-256 nguồn:
`3574569b790442e6eb54a3f2581dc12b12882bf7add8b310ee46834f2e917284`.
Tiến trình, binary và số đo đều giả, tạo bốn khối/hai cặp; đây không phải lần
chạy đèn. Test bao phủ chứng nhận, thứ tự bằng chứng, tiến trình/show khớp,
khôi phục trạng thái ban đầu, lỗi dọn dẹp, diagnostics tùy chọn, tách nhóm, nhãn
trang của cả hai chế độ và từ chối dấu synthetic gốc của producer.
