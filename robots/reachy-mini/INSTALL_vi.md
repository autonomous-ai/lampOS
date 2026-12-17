# Cài pai trên Reachy Mini Wireless

Trình cập nhật giữ nguyên tên `lamp-update`, đường dẫn và các thiết lập riêng.

Giữ nguyên Debian 13 arm64, NetworkManager, dịch vụ và bộ điều khiển động cơ
của Pollen. Không ghi ảnh hệ điều hành lên robot. Chạy trình cài trên robot
với quyền root. Trình cài dùng môi trường Python riêng.

## Ghi lại trạng thái ban đầu

Từ thư mục này trên máy tính tin cậy, dùng bí danh SSH đã xác minh.
Lưu kết quả trên máy tính trước khi cài đặt hoặc mượn thiết bị.

```sh
ssh -o BatchMode=yes "$REACHY" 'python3 -I -B -' < reachy/inventory.py > before.json
```

Lệnh chỉ đọc trạng thái hệ thống và dịch vụ, không mở luồng âm thanh,
hình ảnh hay điều khiển động cơ. Giá trị null nghĩa là chưa xác định.
Có thiết bị video chưa đủ để xác nhận camera hoạt động. Dừng nếu còn
dưới 2048 MiB, dịch vụ Pollen không chạy, hoặc thiết bị âm thanh và hình
ảnh không khả dụng hay đã được nhả. Xác nhận bên đang dùng thiết bị
trước khi đổi trạng thái. Sau khi thử, chạy lại và lưu vào tệp khác để
đối chiếu với trạng thái ban đầu.

## Chuẩn bị

Dùng mã nguồn tin cậy có `robot.toml`, `ROBOT.md`, `body/main.py` và `body/motion.py`.
Kênh phát hành có chữ ký và `lamp-update` arm64 cùng phiên bản đều phải hỗ trợ
`--robot`, các tệp đánh dấu bộ phận, cơ chế giữ nguyên cấu hình máy Pollen
và trình điều khiển rpicam. Không dùng bản chỉ dành cho Lamp.

- Kiểm tra `reachy-mini-daemon.service`, Python 3 có venv, systemd, ALSA,
  `flock`, `tar`, `zstd`, `/usr/bin/rpicam-vid` và dung lượng cho bản phát hành
  cùng các mô hình. Trình cài chỉ kiểm tra ngưỡng tối thiểu 2 GiB.
- Chuẩn bị thư mục tin cậy chứa `lamp-update`, `pai-bus` arm64 và `wheels/`.
  Trên máy Debian 13 arm64 tương ứng, từ thư mục gốc của kho mã, chạy
  `python3 -m pip wheel -w wheels reachy-mini==1.16.0 numpy scipy`.
  Lấy khóa công khai từ nguồn độc lập.
- Để dùng cử chỉ ghi sẵn, lưu thư viện cảm xúc Pollen vào bộ nhớ đệm
  Hugging Face tại `/opt/pai/robots/reachy-mini/huggingface` cho tài khoản
  `pai` đọc. Các tư thế cơ bản vẫn hoạt động khi thiếu thư viện.

## Cài và kiểm tra

Khi cài lại, dừng `pai.target` trước. Thay đường dẫn ví dụ bằng thư mục
thật, URL kênh HTTPS hoặc file kết thúc bằng dấu gạch chéo và khóa phù hợp.

```sh
sudo robots/reachy-mini/install.sh /mnt/build file:///mnt/channel/ /mnt/trust/key.pub
sudo systemctl status pai.target pai-voice pai-ears pai-eyes pai-body
```

Trình cập nhật xác thực chữ ký, cài chương trình, tài khoản, mô hình và dịch vụ,
chép `robot.toml` và `ROBOT.md` vào `/etc/pai/` và đồng bộ `/etc/pai/parts/`.
Giữ dịch vụ bàn giao thiết bị để trình cập nhật nhận diện máy Pollen và giữ
nguyên DNS, đồng hồ, DHCP và sysstat.

Trình cài chỉ khởi động các dịch vụ sau khi thiết lập tạo
`/var/lib/pai-setup/done`. Trên máy mới, cấu hình thông tin xác thực giọng
nói và chủ sở hữu riêng, sau đó chạy `sudo systemctl start pai.target`.
Không tự tạo tệp báo hoàn tất. Điểm phát Wi-Fi của Lamp bị vô hiệu hóa.

Reachy không có công tắc micrô. Dịch vụ `pai-reachy-privacy.service`
chạy `pai-controls` để phát trạng thái mà không đọc GPIO hay cảm ứng.
Voice và Ears cùng dùng chế độ `no-slide`. Voice cần bản tin `controls/state`
còn hiệu lực và sự cho phép của bộ điều khiển. Trạng thái tắt micrô được lưu
tại `/var/lib/pai/voice/mute/record.json`. Ears chỉ thu khi Voice còn cấp
quyền. Khi tắt micrô hoặc mất bản tin mới, cả hai ngừng thu. Chỉ xem trạng
thái dịch vụ chưa đủ để xác nhận micrô hoạt động.

Giọng nói và tai dùng bí danh ALSA riêng cho thẻ Audio. Camera và âm thanh
chờ Pollen xác nhận bàn giao. Để trả thiết bị, chạy
`sudo systemctl stop pai.target` và kiểm tra `released: false` bằng
`curl -fsS http://127.0.0.1:8000/api/media/status`. Nếu lỗi, xem
`journalctl -u pai-reachy-media`.

Trong container Debian 13 arm64 dùng một lần, không chạy systemd làm PID 1,
gắn kho mã chỉ đọc tại `/src`, cài `python3 systemd alsa-utils gcc libc6-dev`
rồi chạy `bash /src/robots/reachy-mini/reachy/test-container.sh`. Bài kiểm tra
ghi vào thư mục hệ thống trong container và mô phỏng kênh phát hành, cài SDK,
camera, dịch vụ Pollen và systemctl. Cần kiểm tra phần cứng riêng.
