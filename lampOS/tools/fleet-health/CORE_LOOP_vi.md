# Bảng A/B vòng lặp lõi

Mở `core-loop.html` từ scorecard. R0 là bản tích hợp có đo đạc với vòng lặp tắt,
**không phải stable đang cài**. R dùng cùng manifest, bật vòng lặp. Không kết nối
đèn, gọi mô hình hay thu thập qua mạng. [English](CORE_LOOP.md).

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
dạng lại bị từ chối. Đầu vào synthetic/not-field-evidence bị từ chối. Không đưa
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

Bắt buộc có bằng chứng khôi phục sản phẩm đã cài ở cuối phiên, kiểm tra riêng
với bằng chứng các nhánh tích hợp. Schema khôi phục không có hash manifest:
kiểm tra phase/arm, dấu khôi phục, định danh build khớp, hash staged và bằng chứng
binary đang chạy từ bản đã cài. Thiếu hoặc bị từ chối khôi phục sẽ loại phiên;
không bỏ bằng chứng để làm phiên đạt.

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
