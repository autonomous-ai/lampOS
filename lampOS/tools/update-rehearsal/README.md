# Update rehearsal trial

Only on a disposable ARM64 Linux VM with rootful Docker, systemd-container
and sudo. Supply the trusted update public key for the standard trial.
Run `bash lampOS/tools/update-rehearsal/run.sh /path/to/key.pub`. No login,
pairing or private keys in the guest. The signed releases point at public
HTTPS files, so each fresh nspawn guest uses a separate Docker network
namespace with outbound connectivity. No published ports or host mounts.

Each trial installs 21161 with its verified updater, starts the listed
services, then invokes the installed updater once with the pinned release URL.

Three guest prerequisites came from the first trials.

- Complete setup and record “later” for all nine steps in `/var/lib/lampOS/voice/onboarding/progress.json`. A setup marker alone leaves the walk pending and holds the round.
- Wait for kernel uptime of at least 181 seconds. The updater reserves the first 180 seconds for a possible setup reset.
- Create the image directory `/usr/local/libexec` as root:root, mode 0755. Without it, the settings writer’s required `ReadWritePaths` mount fails with `226/NAMESPACE` before the NPU can restart.

On a successful updater handoff, require confirmation and the same build
up to date. An already-current reply alone cannot pass.
The positive control is 21214. The negative control is a 21208 NPU rollback,
healthy previous build and refusal on a repeat. This does not exercise
hardware, paired services, the promotion channel or long-term recovery.

## Testing an updater before publication

Run `bash run.sh KEY_PUB ARM64_BINARY SHA256 SOURCE_COMMIT [legacy]` with
an updater built from the reviewed source on the trusted builder. The
source commit labels the log. Verify the supplied digest independently.
The host and guest check the binary before use. After installing 21161
the guest moves only the updater symlink to a separate build directory.
Both rounds still use the original signed releases. This tests the new
updater as the running program, not its delivery by an older updater.

For the migration change append `legacy`. The first guest also runs
`serve` in a separate test root with a copy of the old GitHub stable unit
and the obsolete switch off. Require both the CDN drop-in and the running
process's new URL within 150 seconds. This checks live signed feeds and
re-exec. A mirror behind GitHub must be investigated before retrying.

## Thử cập nhật

Chỉ chạy trên máy ảo Linux ARM64 dùng một lần. Chỉ cấp khóa công khai.
Không đăng nhập, ghép đôi hay đưa khóa riêng vào máy khách. Mỗi lượt cài
21161 trong máy khách mới, tải bản phát hành qua HTTPS rồi chạy trình cập
nhật thật. Kiểm tra 21214 và việc quay lại bản cũ khi NPU của 21208 lỗi.

Ba điều kiện trong máy khách được xác định qua các lần chạy đầu tiên.

- Đánh dấu đã thiết lập và ghi “để sau” cho cả chín bước trong `/var/lib/lampOS/voice/onboarding/progress.json`. Nếu chỉ có dấu thiết lập, đèn vẫn chờ hoàn tất hướng dẫn.
- Đợi máy chạy đủ 181 giây. Trình cập nhật dành 180 giây đầu để ứng dụng thiết lập có thể đặt lại đèn.
- Tạo thư mục `/usr/local/libexec` với chủ sở hữu root:root và quyền 0755 như trên ảnh hệ thống. Nếu thiếu, dịch vụ ghi cấu hình không gắn được đường dẫn trong `ReadWritePaths` và báo `226/NAMESPACE` trước khi NPU khởi động lại.

Nếu trình cập nhật tự thay thế, bản mới phải xác nhận thành công.
Không kiểm tra phần cứng, dịch vụ cần ghép đôi hay phục hồi dài hạn.


Để thử chương trình cập nhật trước khi phát hành, chạy
`bash run.sh KEY_PUB ARM64_BINARY SHA256 SOURCE_COMMIT [legacy]`.
Kiểm tra mã băm độc lập. Sau khi cài 21161, máy khách chỉ đổi liên kết
đến chương trình đã kiểm tra. Hai lượt vẫn dùng bản phát hành đã ký.
Thêm `legacy` để kiểm tra cả tệp cấu hình và tiến trình chuyển từ GitHub
sang CDN trong 150 giây với công tắc cũ đã tắt.
