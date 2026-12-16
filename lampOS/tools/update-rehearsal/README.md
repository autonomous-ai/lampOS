# Update rehearsal trial

Only on a disposable ARM64 Linux VM with rootful Docker, systemd-container
and sudo. Supply the trusted update public key as the only external input.
Run `bash lampOS/tools/update-rehearsal/run.sh /path/to/key.pub`. No login,
pairing or private keys in the guest. The signed releases point at public
HTTPS files, so each fresh nspawn guest uses a separate Docker network
namespace with outbound connectivity. No published ports or host mounts.

Each trial installs 21161 with its verified updater, starts the listed
services, then invokes the installed updater once with the pinned release URL.
The fixture marks setup complete and records “later” for all nine onboarding
steps. It waits until kernel uptime reaches 181 seconds before starting the
round. A missing walk record or an earlier start holds the real switch.
On a successful updater handoff, require confirmation and the same build
up to date. An already-current reply alone cannot pass.
The positive control is 21214. The negative control is a 21208 NPU rollback,
healthy previous build and refusal on a repeat. This does not exercise
hardware, paired services, the promotion channel or long-term recovery.

## Thử cập nhật

Chỉ chạy trên máy ảo Linux ARM64 dùng một lần. Chỉ cấp khóa công khai.
Không đăng nhập, ghép đôi hay đưa khóa riêng vào máy khách. Mỗi lượt cài
21161 trong máy khách mới, tải bản phát hành qua HTTPS rồi chạy trình cập
nhật thật. Kiểm tra 21214 và việc quay lại bản cũ khi NPU của 21208 lỗi.
Ghi “để sau” cho chín bước hướng dẫn và đợi máy chạy đủ 181 giây trước
khi cập nhật. Nếu trình cập nhật tự thay thế, bản mới phải xác nhận thành công.
Không kiểm tra phần cứng, dịch vụ cần ghép đôi hay phục hồi dài hạn.
