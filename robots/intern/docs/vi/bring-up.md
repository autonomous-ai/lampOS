# Thiết lập Intern 2 trên Orange Pi 4 Pro

[English](../bring-up.md) · [Cấu hình](../../robot.toml) · [An toàn](../../SAFETY.md)

[Intern 2](https://www.autonomous.ai/intern) là kim tự tháp có chóp phát sáng,
hai micrô và loa 5 W. Kế hoạch dưới đây chạy lần đầu trên máy thật ngày
17/12/2026: xem [Lần chạy đầu trên Intern 2 thật](#lần-chạy-đầu-trên-intern-2-thật).

## Phần còn thiếu đầu tiên — đèn ở chóp

[Bảng mạch v1](https://github.com/autonomous-ai/physical-ai/blob/40fce18/hal/board/boards.json)
đặt đèn WS2812 của `orangepi_sun60` trên `/dev/spidev3.0`. [Voice](../../../../os/crates/ring/src/linux.rs)
mở đúng thiết bị đó. Tuy nhiên [cấu hình Intern v1](https://github.com/autonomous-ai/physical-ai/blob/40fce18/robots/intern-v2/presets.json)
đặt 16 điểm sáng, còn [Lamp](../../../lamp/presets.json) và [bộ mã hóa v2](../../../../os/crates/ring/src/lib.rs)
dùng 32. Trước khi khai báo `[light]`, cần cho bộ mã hóa dùng `light.pixels`
kể cả khi tắt đèn, giữ mặc định của Lamp và kiểm tra dây nối, số đèn, độ sáng
cùng khả năng tắt hẳn khi dừng. Nếu xác nhận đúng, dùng `pixels = 16` và
`spi = "/dev/spidev3.0"`. Chưa bật `pai-expression`.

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
| Tin nhắn và tác vụ | [pai-tasks](../../../../os/crates/tasks/src/main.rs) đọc lựa chọn ưu tiên OpenClaw. Cần thiết lập riêng OpenClaw và cổng kết nối. Cấu hình này chưa kết nối tài khoản Telegram, Slack hay Discord. |
| Micrô và loa | `pai-voice` xử lý hội thoại và phát âm thanh. Cần cấu hình ALSA và nhà cung cấp dịch vụ thoại. |
| Âm thanh trong phòng | [pai-ears](../../../../os/crates/ears/src/main.rs) báo mức âm và tiếng động đột ngột. Trên máy không có công tắc trượt, cần xin phép riêng để phân loại âm thanh. Không có mục cảm biến chung. |
| Camera | Trang sản phẩm và bảng mạch không xác định camera. ROBOT.md của v1 ghi không có camera. Các hiệu ứng v1 chứa cả trường camera và servo. Không thể suy ra phần cứng từ hiệu ứng. Bỏ `[eyes]` và `pai-eyes`. |
| Nút và quyền riêng tư | [Nút Intern v1](https://github.com/autonomous-ai/physical-ai/blob/40fce18/robots/intern-v2/gpio_button.json) dùng chip 1, chân 9. [Lamp](../../../lamp/gpio_button.json) dùng chip 0, chân 99 và 100. Trên Lamp, chip 1 chân 9 là [công tắc riêng tư](../../../lamp/privacy_button.json). Chưa rõ chức năng trên Intern 2 nên bỏ `[controls]`. |
| Thành phần khác | Không có chuyển động hay màn hình. Chưa xác nhận cảm biến không khí I2C0. Bỏ `pai-body` và `pai-air`. |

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
   `~/harnesses/pai-tasks/lamp` của tài khoản dịch vụ. Giữ nguyên chỉ dẫn do v2
   tạo và `/var/lib/pai-openclaw/state`. Chưa xác minh khả năng tự động nhập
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
qua nguồn độc lập. Khi cài lại, dừng `pai.target` trước và đối chiếu khóa
cùng danh tính máy đã cài. Ví dụ dưới đây dùng hệ thống mới và bộ cài đã gắn.

```sh
sudo install -d /etc/lampOS/update
sudo install -m 644 /mnt/trust/key.pub /etc/lampOS/update/key.pub
sudo /mnt/build/lamp-update install --channel-url file:///mnt/channel/ \
  --key-file /etc/lampOS/update/key.pub --setup off \
  --robot "$PWD/robots/intern/robot.toml"
cmp robots/intern/robot.toml /etc/pai/robot.toml
cmp robots/intern/ROBOT.md /etc/pai/ROBOT.md
ls -l /etc/pai/parts/
```

Chỉ được có hai tệp rỗng `ears` và `voice`. **Giữ nhóm dịch vụ ở trạng thái
dừng** đến khi có các cấu hình sau. Thư mục này chưa có trình cài riêng.

- Đối chiếu [ALSA của Lamp](../../../lamp/rootfs/etc/asound.conf) với thiết bị thực.
  Ánh xạ `device_micro1` cho Ears, `device_micro2` cho Voice và `device_speaker`
  cho loa. Kiểm tra thu đồng thời và bỏ lệnh chỉnh âm lượng C-Media nếu khác máy.
- Nếu không có công tắc trượt, điều chỉnh [dịch vụ phát trạng thái không dùng chân GPIO](../../../reachy-mini/reachy/pai-reachy-privacy.service)
  và [các phụ thuộc](../../../../os/deploy/robots/reachy-mini/privacy.conf) cho Intern.
  Bỏ đường dẫn và điều kiện riêng của Reachy. Đặt `PAI_PRIVACY_CONTROLS=no-slide`
  cho dịch vụ này, Voice và Ears. Giữ trạng thái tắt micrô qua các lần khởi động.
  Voice cần `controls/state` còn hiệu lực và Ears cần quyền còn hạn do Voice cấp.
- Kiểm tra [dịch vụ Voice](../../../../os/deploy/product/pai-voice.service).
  Bỏ `--ring-channel-ceiling 30` trong cấu hình riêng của Intern và chặn mọi
  thao tác ghi SPI chưa kiểm chứng. Không thể chỉ dựa vào việc thiếu dấu light.
  Thiết lập chủ máy, mạng, dịch vụ thoại và tác nhân. Không tự tạo dấu hoàn tất.

## Kiểm tra sau khi thiết lập

```sh
sudo systemctl daemon-reload
sudo test -f /var/lib/pai-setup/done && sudo systemctl start pai.target
sudo systemctl status pai.target pai-voice pai-ears pai-tasks
sudo /opt/pai/selftest/current/pai-selftest --check-parts --bus-root /run/pai-bus
```

Khi được phép, thử nhắn tin mà loa vẫn im lặng, trả lời bằng giọng nói và
phát hiện âm thanh. Kiểm tra micrô vẫn tắt sau khi khởi động lại dịch vụ,
máy ngừng thu khi mất trạng thái quyền riêng tư và `systemctl is-active pai-eyes`
báo dịch vụ không hoạt động. Nếu lỗi, chạy `sudo systemctl stop pai.target`.

## Lần chạy đầu trên Intern 2 thật

Thứ Năm 17/12/2026, một Intern 2 ở văn phòng (Orange Pi 4 Pro, Orange Pi
1.0.6 Bookworm, đang chạy phần mềm thế hệ đầu) nhận bản có chữ ký 21827 ngay
trên thẻ nhớ của nó, và vẫn giữ được khả năng quay về thế hệ đầu. Sau đó
`pai say` nói từ máy tính. Các bước theo thứ tự:

1. **Ghi lại và sao lưu** trạng thái dịch vụ v1, `/etc/asound.conf` và thiết
   lập Wi-Fi. Không xóa hay vô hiệu hóa gì của v1.
2. **Cài** khi v1 vẫn chạy, như ở [Chuẩn bị và cài đặt](#chuẩn-bị-và-cài-đặt)
   (`--setup off --robot robots/intern/robot.toml`). Kết quả có hai tệp đánh dấu
   `ears` và `voice`. Trên máy có khóa thiết bị v1, sản phẩm tự mang khóa sang
   Voice và Policy. Không ai chép khóa bằng tay. Trình cài cũng bật
   `lamp-update.service` (tự cập nhật) và ghi thiết lập resolvconf, dhcpcd và
   đồng bộ giờ.
3. **Dịch vụ quyền riêng tư.** Intern không có công tắc micrô. Cài dịch vụ phát
   trạng thái không dùng chân GPIO, chuyển thể từ bản của Reachy
   (`pai-controls serve --enable` dưới tài khoản `pai`,
   `PAI_PRIVACY_CONTROLS=no-slide`, chỉ chạy khi có tệp đánh dấu voice và không
   có tệp đánh dấu controls). Thêm drop-in cho Voice và Ears để yêu cầu dịch vụ
   đó và đặt `no-slide`. Thư mục này chưa có các tệp đó.
4. **Âm thanh.** Tệp `/etc/asound.conf` có sẵn trên máy đã đặt tên
   `device_speaker` (codec ES8389), `device_micro1` (micrô trên bo mạch) và
   `device_micro2` (micrô USB, mã thẻ `Device`). v2 dùng nguyên các tên này:
   Voice nghe ở `device_micro2`, Ears ở `device_micro1`.
5. **Dừng v1, không vô hiệu hóa.** Voice không khởi động khi `hal`,
   `os-server`, `led-boot` hoặc `led-shutdown` còn chạy:
   `sudo systemctl stop hal.service os-server.service`. Khi đó cả hai thẻ âm
   thanh được giải phóng (`/proc/asound/card*/pcm0*/sub0/status` báo `closed`).
6. **Thiết lập trên mạng đang dùng**, không bật điểm phát và không đổi Wi-Fi:
   `pai-setup online` (#11413), với tệp thiết lập
   `os/crates/setup/fixtures/serve-own-page.json`. Để trống khóa thì giữ khóa
   trình cài đã mang sang.

   ```sh
   echo '{"timezone": "Asia/Ho_Chi_Minh"}' |
     sudo pai-setup online --config os/crates/setup/fixtures/serve-own-page.json --enable
   ```

7. **Khởi động:** `sudo systemctl start pai.target`. Trình cài bật
   `pai-setup-done.path` nhưng không khởi động nó. Voice, ears, name, bridge,
   health, tasks và dịch vụ quyền riêng tư phải đang chạy; eyes và body thì
   không.
8. **Từ máy tính**, ghi cùng một robot trong cả hai lệnh:

   ```sh
   pai hello <intern>
   pai say --robot <intern> "Hello, I am Intern, now on the new OS."
   ```

   Nếu không ghi tên, `pai` có thể chọn trình mô phỏng hoặc một robot khác đã
   lưu. Máy Mac có thể chặn Python của agent truy cập mạng nội bộ: chuyển tiếp
   cổng của bridge qua SSH (`ssh -N -L 8765:127.0.0.1:8765 <user>@<intern>`) và
   dùng `127.0.0.1:8765` làm `<intern>` trong cả hai lệnh.

Kết quả quan sát:

- **Đèn.** Voice mở `/dev/spidev3.0` và thắp chóp trong lúc trò chuyện, vẫn với
  khung 32 điểm ảnh nêu ở [Phần còn thiếu đầu tiên](#phần-còn-thiếu-đầu-tiên--đèn-ở-chóp).
  Cần nhìn trực tiếp vào chóp để xác nhận.
- **`pai say`.** Lần đầu trả về `outcome: dropped`, `why: user_interrupted`:
  tiếng ồn trong phòng bị coi là có người nói chen. Lần thử lại vài giây sau,
  cùng robot, trả về `outcome: spoken`.
- **`pai hello <intern>`** báo lỗi "body/mood failed: no such socket". Bridge
  liệt kê `body/mood` và `body/gaze` dù không có phần thân, nên CLI cố gật đầu
  thay vì báo robot không gật được (bản sửa: #11450).
- **Name tự nghe chính nó.** Mỗi lần `pai-voice` khởi động lại đều phát lại lời
  chào đầu tiên, và name kích hoạt theo lời chào đó cả hai lần
  (`not_while_speaking=off`).
- **Tiếng ồn mở lượt nghe.** Tiếng ồn trong phòng mở nhiều lượt nghe ngắn
  không có lời (trung vị 140 ms tiếng nói mỗi lượt).
- **Đường micrô hoạt động tốt.** Một thông báo tiếng Anh của chính robot, phát
  qua loa và thu qua `device_micro2` ở 16 kHz mono (định dạng chuyển giọng nói
  thành văn bản cần), được `pai-voice stt-check` trả lại đầy đủ. Vẫn cần thử
  trò chuyện với người thật.
- **Loa** thỉnh thoảng bị thiếu dữ liệu khi rảnh và tự nạp lại.
- **Nút bấm** chưa được đọc: không có phần controls, và các phím media của
  micrô USB chưa được dùng.

Để trả máy về v1: `sudo systemctl stop pai.target`, rồi
`sudo systemctl start hal.service os-server.service`.
Lưu ý khi khởi động lại: v1 và `pai.target` đều được bật. Khi khởi động máy cả
hai cùng chạy, và Voice không chạy cạnh HAL.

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
