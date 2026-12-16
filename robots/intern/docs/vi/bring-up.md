# Thiết lập Intern 2 trên Orange Pi 4 Pro

[English](../bring-up.md) · [Cấu hình](../../robot.toml) · [An toàn](../../SAFETY.md)

[Intern 2](https://www.autonomous.ai/intern) là kim tự tháp có chóp phát sáng,
hai micrô và loa 5 W. Đây là kế hoạch thử nghiệm, chưa chạy trên máy thật.

## Phần còn thiếu đầu tiên — đèn ở chóp

[Bảng mạch v1](https://github.com/autonomous-ai/physical-ai/blob/40fce18/hal/board/boards.json)
đặt đèn WS2812 của `orangepi_sun60` trên `/dev/spidev3.0`. [Voice](../../../../os/crates/ring/src/linux.rs)
mở đúng thiết bị đó. Tuy nhiên [cấu hình Intern v1](https://github.com/autonomous-ai/physical-ai/blob/40fce18/robots/intern-v2/presets.json)
đặt 16 điểm sáng, còn [Lamp](../../../lamp/presets.json) và [bộ mã hóa v2](../../../../os/crates/ring/src/lib.rs)
dùng 32. Trước khi khai báo `[light]`, cần cho bộ mã hóa dùng `light.pixels`
kể cả khi tắt đèn, giữ mặc định của Lamp và kiểm tra dây nối, số đèn, độ sáng
cùng khả năng tắt hẳn khi dừng. Nếu xác nhận đúng, dùng `pixels = 16` và
`spi = "/dev/spidev3.0"`. Chưa bật `lamp-expression`.

## Dùng chung phần nào với Lamp?

Hai máy cùng họ Orange Pi 4 Pro. Có thể tham khảo [quy trình tạo ảnh đĩa](../../../lamp/imager/README.md)
với ảnh nền `golden-opi-dev.img.xz`, ALSA, systemd, SPI3 và bản phát hành arm64
đã ký. [Trình tạo ảnh Lamp](../../../lamp/imager/build-orangepi-v2.sh) bật cả
`spi3-cs0-cs1-spidev` lẫn `i2c0`, lấy tệp từ rootfs và các bản ghi đè của Lamp
theo [danh sách](../../../../os/deploy/image/shipped.json), rồi chạy
`lamp-update install --setup on` không kèm `--robot`. Trên máy mới, [trình cài](../../../../os/crates/update/src/install/profile.rs)
sẽ chọn Lamp. **Không ghi ảnh Lamp nguyên bản lên Intern.** Cần kiểm tra ảnh
nền trên Intern, chọn riêng cấu hình âm thanh và chân GPIO, rồi truyền
`robots/intern/robot.toml` cùng tệp ROBOT.md cạnh nó khi cài.

## Các thành phần

| Thành phần | Chương trình OS v2 và giới hạn |
| --- | --- |
| Tin nhắn và tác vụ | [lamp-tasks](../../../../os/crates/tasks/src/main.rs) đọc lựa chọn ưu tiên OpenClaw. Cần thiết lập riêng OpenClaw và cổng kết nối. Cấu hình này chưa kết nối tài khoản Telegram, Slack hay Discord. |
| Micrô và loa | `lamp-voice` xử lý hội thoại và phát âm thanh. Cần cấu hình ALSA và nhà cung cấp dịch vụ thoại. |
| Âm thanh trong phòng | [lamp-ears](../../../../os/crates/ears/src/main.rs) báo mức âm và tiếng động đột ngột. Trên máy không có công tắc trượt, cần xin phép riêng để phân loại âm thanh. Không có mục cảm biến chung. |
| Camera | Trang sản phẩm và bảng mạch không xác định camera. ROBOT.md của v1 ghi không có camera. Các hiệu ứng v1 chứa cả trường camera và servo. Không thể suy ra phần cứng từ hiệu ứng. Bỏ `[eyes]` và `lamp-eyes`. |
| Nút và quyền riêng tư | [Nút Intern v1](https://github.com/autonomous-ai/physical-ai/blob/40fce18/robots/intern-v2/gpio_button.json) dùng chip 1, chân 9. [Lamp](../../../lamp/gpio_button.json) dùng chip 0, chân 99 và 100. Trên Lamp, chip 1 chân 9 là [công tắc riêng tư](../../../lamp/privacy_button.json). Chưa rõ chức năng trên Intern 2 nên bỏ `[controls]`. |
| Thành phần khác | Không có chuyển động hay màn hình. Chưa xác nhận cảm biến không khí I2C0. Bỏ `lamp-body` và `lamp-air`. |

Cần kiểm tra riêng iMessage, bảng điều khiển web và tác nhân theo từng phiên bản.
Nếu chủ máy dùng Hermes, kiểm kê cả `/root/.hermes/memories/` khi chuyển dữ liệu.

## Bảo toàn dữ liệu trước khi cài

1. Ngừng nhận việc mới và ghi lại những kết quả đang chờ gửi. Giữ nguyên thiết bị
   lưu trữ cũ, ngắt kết nối và cất an toàn để có thể quay lại v1. Dùng thẻ khác
   cho v2. Không chạy đồng thời hai bản với cùng tài khoản.
2. Cùng chủ máy xác định tác nhân và các kênh đang dùng. [Danh sách tệp v1](https://github.com/autonomous-ai/physical-ai/blob/40fce18/docs/developer-guide.md)
   ghi cấu hình thiết bị, mạng, mô hình và kênh liên lạc trong `/root/config/config.json`.
   Giữ thông tin đăng nhập trên bản gốc. Cấp quyền lại cho từng tài khoản một cách
   riêng tư. [Trình cập nhật](../../../../os/crates/update/src/install.rs) có thể
   đọc khóa thiết bị v1 có sẵn tại chỗ. Thẻ mới cần được thiết lập riêng.
3. Chép dữ liệu công việc đã được duyệt và không chứa bí mật từ
   `/root/.openclaw/workspace/` vào thư mục riêng tạm thời trên thẻ mới. Bao gồm
   tệp dự án, USER.md, MEMORY.md, ghi chú hằng ngày, chỉ dẫn và kỹ năng tùy chỉnh.
   Nếu dùng tác nhân khác, kiểm tra thư mục làm việc thực tế. Chỉ khi được đồng ý
   mới lưu [lịch sử phiên](https://github.com/autonomous-ai/physical-ai/blob/40fce18/docs/agent-compaction.md)
   trong `/root/.openclaw/agents/main/sessions/` cùng thông tin, tùy chọn và
   nhật ký từng người trong `/root/local/users/`. Giữ bản gốc nhạy cảm ngoại tuyến.
   Rà soát thiết bị đã ghép đôi, lời nhắc và công việc định kỳ.
4. Đối chiếu riêng số tệp và tổng kiểm tra. Hợp nhất dữ liệu đã duyệt vào
   [thư mục tác vụ](../../../../os/crates/tasks/src/runtime.rs)
   `~/harnesses/lamp-tasks/lamp` của tài khoản dịch vụ. Giữ nguyên chỉ dẫn do v2
   tạo và `/var/lib/lampos-openclaw/state`. Chưa xác minh khả năng tự động nhập
   phiên, hồ sơ người dùng hay lịch. Tạo lại mỗi việc đã duyệt đúng một lần.
   Cùng chủ máy kiểm tra một dự án quen thuộc và một tin nhắn trả lời riêng.
   Giữ lại v1. Nếu cần quay lại, dừng v2 trước khi lắp thẻ cũ.

## Chuẩn bị và cài đặt

Dùng thẻ riêng với Debian arm64 tương thích Orange Pi 4 Pro, systemd,
công cụ ALSA, tar, zstd và đủ chỗ cho bản phát hành cùng mô hình. Kiểm tra
`/proc/device-tree/model`, `dpkg --print-architecture`, `arecord -l` và
`aplay -l`. Dừng nếu thiếu phần cứng âm thanh. Voice là bắt buộc.

Chỉ tham khảo quy trình cập nhật có chữ ký trong [trình cài Reachy](../../../reachy-mini/install.sh).
Dịch vụ nền và cơ chế bàn giao thiết bị đa phương tiện dành riêng cho Reachy.
Dùng trình cập nhật arm64 tin cậy có `--robot`, kênh phát hành tương ứng đã ký
với các dịch vụ đọc dấu thành phần, cùng khóa công khai nhận
qua nguồn độc lập. Khi cài lại, dừng `lampos.target` trước và đối chiếu khóa
cùng danh tính máy đã cài. Ví dụ dưới đây dùng hệ thống mới và bộ cài đã gắn.

```sh
sudo install -d /etc/lampOS/update
sudo install -m 644 /mnt/trust/key.pub /etc/lampOS/update/key.pub
sudo /mnt/build/lamp-update install --channel-url file:///mnt/channel/ \
  --key-file /etc/lampOS/update/key.pub --setup off \
  --robot "$PWD/robots/intern/robot.toml"
cmp robots/intern/robot.toml /etc/lampOS/robot.toml
cmp robots/intern/ROBOT.md /etc/lampOS/ROBOT.md
ls -l /etc/lampOS/parts/
```

Chỉ được có hai tệp rỗng `ears` và `voice`. **Giữ nhóm dịch vụ ở trạng thái
dừng** đến khi có các cấu hình sau. Thư mục này chưa có trình cài riêng.

- Đối chiếu [ALSA của Lamp](../../../lamp/rootfs/etc/asound.conf) với thiết bị thực.
  Ánh xạ `device_micro1` cho Ears, `device_micro2` cho Voice và `device_speaker`
  cho loa. Kiểm tra thu đồng thời và bỏ lệnh chỉnh âm lượng C-Media nếu khác máy.
- Nếu không có công tắc trượt, điều chỉnh [dịch vụ phát trạng thái không dùng chân GPIO](../../../reachy-mini/reachy/lampos-reachy-privacy.service)
  và [các phụ thuộc](../../../../os/deploy/robots/reachy-mini/privacy.conf) cho Intern.
  Bỏ đường dẫn và điều kiện riêng của Reachy. Đặt `LAMP_PRIVACY_CONTROLS=no-slide`
  cho dịch vụ này, Voice và Ears. Giữ trạng thái tắt micrô qua các lần khởi động.
  Voice cần `controls/state` còn hiệu lực và Ears cần quyền còn hạn do Voice cấp.
- Kiểm tra [dịch vụ Voice](../../../../os/deploy/product/lamp-voice.service).
  Bỏ `--ring-channel-ceiling 30` trong cấu hình riêng của Intern và chặn mọi
  thao tác ghi SPI chưa kiểm chứng. Không thể chỉ dựa vào việc thiếu dấu light.
  Thiết lập chủ máy, mạng, dịch vụ thoại và tác nhân. Không tự tạo dấu hoàn tất.

## Kiểm tra sau khi thiết lập

```sh
sudo systemctl daemon-reload
sudo test -f /var/lib/lampos-setup/done && sudo systemctl start lampos.target
sudo systemctl status lampos.target lamp-voice lamp-ears lamp-tasks
sudo /opt/lampOS/selftest/current/lamp-selftest --check-parts --bus-root /run/lampos-bus
```

Khi được phép, thử nhắn tin mà loa vẫn im lặng, trả lời bằng giọng nói và
phát hiện âm thanh. Kiểm tra micrô vẫn tắt sau khi khởi động lại dịch vụ,
máy ngừng thu khi mất trạng thái quyền riêng tư và `systemctl is-active lamp-eyes`
báo dịch vụ không hoạt động. Nếu lỗi, chạy `sudo systemctl stop lampos.target`.

## Biến thể cũ — Raspberry Pi 5

Theo [hướng dẫn v1](https://github.com/autonomous-ai/physical-ai/blob/40fce18/scripts/imager/build-pi5-intern-v2.md),
dùng Raspberry Pi OS Lite Trixie arm64 trên thẻ riêng. Máy đời đầu có
`PI5_NO_AUDIO=1` thiếu micrô và loa nên không dùng được cấu hình này.
Với máy có âm thanh, làm theo quy trình cài bản đã ký ở trên sau khi kiểm tra
ALSA và quyền riêng tư. Nút v1 dùng chip 0 chân 17. Đèn dùng `/dev/spidev0.0`
thay vì SPI3. Cần truyền `light.spi` đến mọi nơi mở thiết bị bên cạnh việc sửa
độ dài khung. Không giả định có camera. Khi được phép, dùng
`/usr/bin/rpicam-vid --list-cameras` cho CSI hoặc `v4l2-ctl --list-devices`
và `lsusb` cho USB. Kiểm tra trình điều khiển và phần cứng nếu kết quả trống.
Giữ Eyes tắt trong cấu hình này.
