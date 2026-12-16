# Cài đặt và kiểm tra Intern trên Raspberry Pi 5

[English](../bring-up.md) · [Cấu hình](../../robot.toml) · [An toàn](../../SAFETY.md)

Intern có hình kim tự tháp màu đen, các mặt có hoa văn và phần chóp mờ
phát sáng màu xanh lam trong [ảnh sản phẩm](../../images/intern.webp).
Hướng dẫn này chưa được thử trên máy thật.

## Phần còn thiếu đầu tiên — đèn ở chóp

[Trình điều khiển v1](https://github.com/autonomous-ai/physical-ai/blob/40fce18/hal/drivers/rgb/rgb_service.py)
trên [Pi 5](https://github.com/autonomous-ai/physical-ai/blob/40fce18/hal/test/test_board.py)
dùng `/dev/spidev0.0` (SPI0 MOSI, GPIO 10) cho đèn WS2812.
[Cấu hình Intern v1](https://github.com/autonomous-ai/physical-ai/blob/40fce18/robots/intern-v2/presets.json)
đặt 16 điểm sáng. Trong v2, tiến trình điều khiển đèn của Voice mở cố định
[`/dev/spidev3.0`](../../../../os/crates/ring/src/linux.rs) và
[bộ mã hóa](../../../../os/crates/ring/src/lib.rs) tạo khung 32 điểm sáng.

Chỉ thêm `[light]` vào `robot.toml` chưa đủ. Cần truyền `light.spi` đến mọi
nơi mở thiết bị và dùng `light.pixels` để xác định độ dài khung, kể cả khung
tắt đèn. Giữ mặc định của Lamp. Trên Pi 5, kiểm tra dây nối, quyền truy cập
SPI0 của dịch vụ, số điểm sáng thực tế, giới hạn độ sáng và việc tắt đèn
khi dừng. Sau khi xác nhận, mới khai báo `[light]` với
`spi = "/dev/spidev0.0"` và `pixels = 16`. Hiện bỏ cả đèn và `lamp-expression`.

## Kiểm tra camera trên từng máy

Cấu hình này chỉ giả định có CSI trên Intern dùng Pi 5 có micrô, loa và
camera nối qua CSI. Chưa xác định được lô máy nào có camera này.
[README của intern-v2 trên nhánh v1](https://github.com/autonomous-ai/physical-ai/tree/40fce18/robots/intern-v2)
nhắc đến thị giác nhưng ROBOT.md ghi máy không có camera.
[Tùy chọn `PI5_NO_AUDIO=1`](https://github.com/autonomous-ai/physical-ai/blob/40fce18/scripts/imager/build-pi5-intern-v2.md)
chỉ nói về âm thanh.

Khi được phép, kiểm tra trước khi cài mà không chụp ảnh.

1. Chạy `/usr/bin/rpicam-vid --list-cameras`. Chỉ giữ `driver = "rpicam"`
   nếu danh sách có cảm biến CSI tương ứng.
2. Kiểm tra camera USB bằng `v4l2-ctl --list-devices` và `lsusb`. Đối chiếu
   thiết bị thu hình với mã hãng và sản phẩm. Chỉ có `/dev/video0` chưa đủ.
   Với USB, thay dòng driver bằng `usb = "vvvv:pppp"` dùng mã thực tế.
3. Nếu không tìm thấy camera, kiểm tra công cụ, trình điều khiển và phần cứng.
   Trên máy không có camera, bỏ toàn bộ bảng `[eyes]` trong bản cấu hình cài đặt.
   Nếu chưa rõ, dừng trước khi cài.

## Các thành phần

| Thành phần | Chương trình OS v2 và giới hạn |
| --- | --- |
| Tin nhắn và tác vụ | [lamp-tasks](../../../../os/crates/tasks/src/main.rs) đọc lựa chọn ưu tiên OpenClaw. Cần thiết lập riêng OpenClaw và cổng kết nối. Cấu hình này chưa kết nối tài khoản Telegram, Slack hay Discord. |
| Micrô và loa | `lamp-voice` xử lý hội thoại và phát âm thanh. Cần cấu hình ALSA và nhà cung cấp dịch vụ thoại. |
| Âm thanh trong phòng | [lamp-ears](../../../../os/crates/ears/src/main.rs) báo mức âm và tiếng động đột ngột. Trên máy không có công tắc trượt, cần xin phép riêng để phân loại âm thanh. Không có mục cảm biến chung. |
| Camera | [lamp-eyes](../../../../os/crates/eyes/src/main.rs) chạy `rpicam-vid` cho CSI khi Voice cấp phép. |
| Nút bấm và tắt micrô | v1 ghi chip GPIO 0, chân 17. Chưa xác minh sơ đồ chân Intern cho `lamp-controls`. Bỏ phần điều khiển vật lý. Vẫn cần dịch vụ phát trạng thái quyền riêng tư. |
| Phần cứng khác | Máy không chuyển động và không có màn hình. Bỏ `lamp-body`. Chưa xác nhận có cảm biến không khí cho `lamp-air`. Các chức năng nhạc, Bluetooth và Buddy của v1 không có mục khai báo tương ứng ở đây. |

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

Dùng Raspberry Pi OS Lite Trixie arm64 mới, có systemd, công cụ ALSA, tar,
zstd và đủ chỗ cho bản phát hành cùng các mô hình. Từ bản mã nguồn tin cậy,
kiểm tra `dpkg --print-architecture`, `arecord -l` và `aplay -l`. Đối chiếu cấu
hình với kết quả kiểm tra camera ở trên. Dừng nếu thiếu phần cứng âm thanh
hoặc cấu hình chưa khớp. Voice là thành phần bắt buộc.

Chỉ tham khảo quy trình cập nhật có chữ ký trong [trình cài Reachy](../../../reachy-mini/install.sh).
Dịch vụ nền và cơ chế bàn giao thiết bị đa phương tiện dành riêng cho Reachy.
Dùng trình cập nhật arm64 tin cậy có `--robot`, kênh phát hành tương ứng đã ký
với các dịch vụ đọc dấu thành phần và hỗ trợ rpicam, cùng khóa công khai nhận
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

Chỉ được có ba tệp rỗng `ears`, `eyes` và `voice`. Máy không có camera phải
thiếu tệp `eyes`. Bỏ qua kiểm tra dịch vụ Eyes và camera bên dưới trên máy đó.

**Chưa khởi động nhóm dịch vụ**
cho đến khi cấu hình máy xong. Thư mục này không kèm trình cài hay tệp ghi đè
cấu hình dịch vụ.

- Ánh xạ `device_micro1` và `device_micro2` vào nguồn thu dùng chung,
  `device_speaker` vào đầu phát. Điều chỉnh [mẫu ALSA](../../../reachy-mini/reachy/asound.conf)
  theo thiết bị và định dạng đã đo. Bỏ lệnh chỉnh âm lượng của Lamp trước khi Ears chạy.
- Nếu không có công tắc trượt, điều chỉnh [dịch vụ phát trạng thái không dùng chân GPIO](../../../reachy-mini/reachy/lampos-reachy-privacy.service)
  và [các phụ thuộc](../../../../os/deploy/robots/reachy-mini/privacy.conf) cho Intern.
  Bỏ đường dẫn và điều kiện riêng của Reachy. Đặt `LAMP_PRIVACY_CONTROLS=no-slide`
  cho dịch vụ này, Voice và Ears. Giữ trạng thái tắt micrô qua các lần khởi động.
  Voice cần `controls/state` còn hiệu lực và Ears cần quyền còn hạn do Voice cấp.
- Không chạy các dịch vụ đặt lại USB và NPU của Lamp. Bỏ biến `LAMP_EYES_NPU`
  cho Eyes và kiểm tra các đầu ra riêng của Lamp đều tắt. Thiết lập riêng chủ máy,
  mạng, nhà cung cấp dịch vụ thoại và tác nhân. Không tự tạo tệp báo thiết lập xong.

## Kiểm tra sau khi thiết lập

```sh
sudo systemctl daemon-reload
sudo test -f /var/lib/lampos-setup/done && sudo systemctl start lampos.target
sudo systemctl status lampos.target lamp-voice lamp-ears lamp-eyes lamp-tasks
sudo /opt/lampOS/selftest/current/lamp-selftest --check-parts --bus-root /run/lampos-bus
```

Khi được phép, thử nhắn tin mà loa vẫn im lặng, nghe một câu trả lời bằng giọng
nói, kiểm tra một sự kiện âm thanh và hình ảnh hiện tại. Xác nhận micrô vẫn tắt
sau khi khởi động lại dịch vụ, máy ngừng thu khi mất trạng thái quyền riêng tư
và camera đóng khi bị thu hồi quyền. Nếu có lỗi, chạy `sudo systemctl stop lampos.target`
và kiểm tra tại chỗ. Phép kiểm tra thụ động không xác nhận được các tương tác này.
