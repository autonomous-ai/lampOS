# 06 — Web app test phần cứng HAT v2 (`code/hat_test/`)

Ứng dụng web một file (`hat_test.py`). Chỉ dùng thư viện chuẩn Python + gói apt, không cần pip. Dùng để kiểm tra toàn bộ phần cứng HAT khi bring‑up và khi kiểm tra QC.

## Cài đặt

```bash
scp -r code/hat_test orangepi@<ip>:~/
ssh orangepi@<ip>
cd ~/hat_test
sudo bash setup_hat_test.sh          # cài gói apt + overlay, rồi: sudo reboot
sudo python3 hat_test.py --port 8080 # chạy tay
sudo bash install_hat_test_service.sh  # hoặc tự chạy khi boot (service hat-test)
```
Mở trình duyệt: `http://<ip-board>:8080`.

> **Không chạy cùng lúc với lelamp hay `lamp-amp-auto`**, vì chúng tranh nhau GPIO, SPI và servo. `lamp-fan` chạy cùng được: trang Nguồn có nút chọn quạt **Tự động / Bằng tay** (mặc định tự động).
> `sudo systemctl stop lamp-lelamp lamp-amp-auto` trước khi test.
> Gỡ service test: `sudo systemctl disable --now hat-test`.

## Các trang

| Trang | Nội dung |
|---|---|
| Tổng quan | Bảng trạng thái mọi khối (OK / lỗi), thông tin board, nhiệt độ SoC |
| Nguồn | 12V_OUT (chỉ đọc). Ampli: tự động / bật tay / mute tay. Quạt: chế độ Tự động (theo nhiệt độ, mặc định) / Bằng tay, thanh tốc độ, RPM, nhiệt SoC |
| Đầu vào | Công tắc gạt (hiện vị trí 1/2), Nút 2, Nút 3, Touch 1, Touch 2 (đếm số lần, thời điểm), log sự kiện |
| LED | Màu, độ sáng, số LED. Hiệu ứng: cầu vồng, chase, RGBW, gradient, LED theo chỉ số, đếm LED. Có xem trước |
| Loa & mic | Chọn card. Thư viện âm thanh test tự tạo (giai điệu, trái/phải, quét tần 60 Hz–16 kHz, bass, nhiễu hồng, tone 1 kHz). Tải lên WAV. Âm lượng. Đồng hồ mức mic (peak/RMS/clip). Ghi âm rồi phát lại ra loa lamp. Nghe trực tiếp mic → loa |
| Camera | Ảnh chụp, đo FPS, chẩn đoán USB/dmesg |
| Servo | Quét ID, thanh trượt vị trí, bật/tắt lực, set zero, đổi ID, calib hành trình, giới hạn góc, điện áp/nhiệt/tải/dòng trực tiếp. Lệnh ghi EEPROM có hộp xác nhận |
| Bus | Quét I2C, loopback UART7, bảng cổng USB của hub + quét lại |
| Cảm biến | SEN63C: PM, RH, T, CO₂ + đồ thị |
| Báo cáo | Checklist QC, xuất ra Markdown |

Giao diện có chế độ sáng, tối và tự động (nút ◐ trên thanh trên cùng).

## API (cho test tự động)

- GET:
  - `/api/state`
  - `/api/info`
  - `/api/sen`
  - `/api/servo`
  - `/api/audio/state`
  - `/api/volume`
  - `/api/cam.jpg`
  - `/api/cam/diag`
  - `/api/gpio/diag`
- POST (JSON):
  - `/api/out` `{name, value}`
  - `/api/fan` `{speed}` hoặc `{mode: "auto"|"manual"}`
  - `/api/led` `{mode, color, count, bright}`
  - `/api/servo` `{action: scan|goto|torque|zero|set_id|calib_start|calib_stop|limits, ...}`
  - `/api/volume`
  - `/api/audio/track`, `/api/audio/record`, `/api/audio/loop`, `/api/audio/mon`
  - `/api/i2c/scan`
  - `/api/uart/loop`
  - `/api/restart`

## Pinmap trong code

Bảng `INPUTS` / `OUTPUTS` ở đầu `hat_test.py` chính là pinmap bản cuối. Khi PCB đổi chân, chỉ cần sửa bảng đó.
