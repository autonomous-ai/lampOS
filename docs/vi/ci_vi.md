# Tích hợp liên tục

`.github/workflows/ci.yml` chạy Go build/vet/test, web build/lint và kiểm tra
Python trên push và pull request. Python dùng 3.12, cùng phiên bản với HAL.

Chạy các kiểm tra Python ở local:

```bash
python3 -B scripts/ci/check_python_syntax.py
python3 -B -m unittest discover -s scripts/ci -p 'test_*.py' -v
python3 -B -m unittest hal.test.test_route_contracts -v
python3 -B -m unittest discover -s runtimes/hermes -p '*_test.py' -v
```

Bước syntax compile **mọi file `.py` được Git quản lý**, bao gồm router HAL
mới, không import thư viện phần cứng và không ghi bytecode. Cần add file mới
vào Git trước khi chạy local. Sai cú pháp decorator làm CI fail; decorator đúng
cú pháp nhưng lỗi khi thực thi vẫn cần test import hoặc test hành vi.

Test khai báo `/emotion` xác nhận handler POST được đăng ký bắt buộc nhận
`EmotionRequest` và khai báo `EmotionResponse`. Nó bắt lỗi decorator từng gắn
nhầm vào `harness_blocks_sleep` dù source vẫn compile được. Đây là hợp đồng
cho endpoint cụ thể, không phải test import toàn bộ route.

Patch Python nhúng của Hermes phải có suite `<patch_stem>_test.py` ở thư mục
gốc `runtimes/hermes/`. CI từ chối script nhúng `*_patch.py` hoặc script trong
`patches/` nếu thiếu suite được discovery tìm thấy hoặc suite không có test.
Suite phải áp dụng patch lên fixture theo cấu trúc upstream, compile source
sau patch, kiểm tra chạy lại và trường hợp anchor không còn phù hợp. Compile
script patch không đủ để kiểm tra Python nằm trong chuỗi replacement.

Test hợp đồng config channel chạy trong `go test ./system/device`, kiểm tra
request rỗng hoặc thay đổi setting không liên quan vẫn giữ config channel,
kể cả field/channel mới được test tự phát hiện. Chúng không thay thế test setup,
chuyển credentials hoặc test channel end-to-end trong PR feature.

CI pass xác nhận các hợp đồng được kiểm tra, không bảo đảm hết mọi bug hoặc
tương thích mọi revision Hermes tương lai. Workflow mới chỉ có hiệu lực khi
được đưa vào branch/merge đang test; kết quả xanh cũ không chứng minh đã chạy
các kiểm tra mới.

## Kiểm thử Rust theo package bị ảnh hưởng của lampOS

Workflow ARM64 vẫn biên dịch và lưu archive cho toàn workspace. Với PR thường,
selector so sánh parent đầu tiên của merge commit với chính merge commit đó,
rồi chọn package thay đổi, toàn bộ package phụ thuộc ngược qua normal/dev/build
và ba package bắt buộc: `lamp-cloud`, `lamp-voice-eval`, `lamp-update`.
Đồ thị dùng workspace_members từ Cargo metadata, bao gồm dependency đổi tên
và chu trình. Test realtime trong các package được chọn vẫn chạy; Clippy nghiêm
ngặt vẫn kiểm tra toàn workspace. PR train, push và lần chạy thủ công full giữ
nguyên phạm vi toàn workspace cùng các điều kiện phát hành.

Chế độ đầy đủ có `mode=full`, `args=--workspace`, `filter=all()`.
Chế độ chọn dùng danh sách `-p name` và filter chính xác `package(=name)`
được sắp xếp, cùng danh mục member từ metadata để kiểm tra dữ liệu truyền.
Không chấp nhận lựa chọn rỗng. Output thiếu, sai định dạng hoặc mâu thuẫn chạy
toàn bộ. Nếu planner lỗi, output dở dang bị bỏ và chuyển sang full; lỗi build,
bộ regression hoặc test vẫn làm job thất bại.

Diff nhị phân phân cách NUL giữ nguyên đường dẫn đặc biệt. Xóa, đổi tên, sao
chép, trạng thái/owner không xác định, thiếu lịch sử, lỗi Git/Cargo, metadata
không hợp lệ, thiếu package bắt buộc hoặc diff rỗng đều chạy full. Manifest,
lockfile, crate dùng chung, đầu vào triển khai/cấu hình, tài liệu Rust đọc và
thay đổi ngoài cây lampOS cũng chạy full. Lỗi Cargo không cần liệt kê lại
package để phục hồi. Summary ghi revision chính xác hoặc `unavailable`, mã
lý do ổn định và đường dẫn/trạng thái/package được sắp xếp, escape an toàn.

Chạy `python3 -B -I .github/scripts/lampos-pr-crates-test.py` tại gốc repo.
ARM64 chạy bộ test không cần dependency này sau checkout, trước thiết lập
Rust. Cả ARM64 và Clippy nhận thay đổi selector và test của nó. Contract nối
đường dẫn tài liệu literal trong Rust qua admission của cả hai workflow đến
lựa chọn full, gồm attention, msgs, setup, skill-format, skills và updates.
Guard Rust `ci_paths.rs` được giữ nguyên; cả hai phép quét không thấy đường
dẫn ghép động, nên phải đăng ký chúng tường minh.

Kiểm chứng Linux hosted và so sánh selected với full là bằng chứng riêng;
test planner cục bộ không chứng minh mức tiết kiệm.

## Kiểm chứng ARM64 đầy đủ hằng đêm

`lampos-nightly.yml` nằm trên nhánh mặc định `lamp-voice`. Lịch `0 19 * * *`
(19:00 UTC, 02:00 giờ Việt Nam) dùng quyền `actions: write` để dispatch
`lampos-arm64.yml` trên `lamp-voice` với `full=true`. Job `start` và trigger
thủ công giữ nguyên hành vi dispatcher lịch sử. Lần chạy full bao gồm test
realtime và giữ cơ chế báo lỗi hiện có của workflow ARM64, có thể tạo issue
hoặc thêm bình luận. Event thủ công được dispatch không thỏa điều kiện publish
chỉ dành cho push; không truyền promotion sequence, nên lần dispatch này không
promote hoặc mirror release.

Thêm file chưa chứng minh GitHub đã đăng ký hay thực thi workflow. Cần quan sát
dispatcher đã đăng ký và lần chạy ARM64 full do nó tạo ra. Đăng ký workflow trên
fork và thực thi hosted vẫn là các điều kiện riêng; thay đổi này không chỉnh
setting repository hay phát hành release.

## Quan sát ownership V1 (chỉ shadow)

`scripts/ci/plan_jobs.py` báo tập job full hoặc selected giả định bên cạnh việc
chạy nguyên vẹn bốn job V1 đã được `ci.yml` nhận. Job độc lập `shadow-plan` không
có job phụ thuộc qua `needs`, điều kiện skip hay bên tiêu thụ output; lỗi của nó
không ngăn hoặc thay thế kiểm tra imager, Go, web, Python. Bộ lọc đường dẫn cấp
workflow không đổi. Go vẫn build rồi vet rồi test; contract ảnh, bảo mật Python,
contract Hermes và build/lint web được giữ nguyên.

Với PR, so sánh merge commit chính xác với parent đầu tiên. Với push, so sánh
commit `before` và head chính xác của event. Thiếu lịch sử shallow hoặc revision
rỗng/toàn số 0 tạo plan full, không tạo lựa chọn rỗng. Diff trạng thái nhị phân
phân cách NUL giữ cả hai đường dẫn rename/copy. Diff rỗng hoặc hỏng, xóa/di chuyển,
trạng thái/owner không rõ, đầu vào root/shared/build/workflow và lỗi Git/planner
đều chọn cả bốn job. Lý do, revision (hoặc `unavailable`), đường dẫn, trạng thái và
owner được sắp xếp ổn định và escape trong summary.

Ownership theo hợp đồng thư mục bảo thủ, không chỉ phần mở rộng: `system`,
`runtimes`, `hal` gồm Go và contract Python; Python/shell/JavaScript/resource nhúng
vẫn gắn với Go owner. `system/web` gồm Go và web. Đầu vào test ảnh gồm imager;
mọi thay đổi `.py` còn gồm gate syntax Python toàn repository. Manifest/lockfile,
file có tên cấu hình, định dạng cấu hình/dữ liệu (JSON/TOML/YAML/INI/CFG) và đầu vào
dùng chung của robot, skill, tài liệu chọn full. Đầu vào
không nhận diện cũng chọn full. Đây là bản đồ tường minh bảo thủ, không phải đồ
thị dependency đầy đủ; reader động hoặc xuyên cây mới cần review trước mọi skip
trong tương lai.

Chạy `python3 -B -I scripts/ci/test_plan_jobs.py` để kiểm tra regression không cần
dependency. Unittest discovery Python hiện có cũng chạy bộ này. Lỗi planner chỉ
ảnh hưởng quan sát; lỗi regression vẫn là lỗi test thông thường. Không tuyên bố
mức tiết kiệm hay tương đương với thực thi selected. Skip job nằm ngoài thay đổi
này và cần bằng chứng cùng phê duyệt riêng.
