# Cài pai trên Reachy Mini Wireless

Trình cập nhật giữ nguyên tên `lamp-update`, đường dẫn và các thiết lập riêng.

Giữ nguyên Debian 13 arm64, NetworkManager, dịch vụ và bộ điều khiển động cơ
của Pollen. Không ghi ảnh hệ điều hành lên robot. Chạy trình cài trên robot
với quyền root. Trình cài dùng môi trường Python riêng.

## Chuẩn bị

Dùng mã nguồn tin cậy có `robot.toml`, `ROBOT.md`, `body/main.py` và `body/motion.py`.
Kênh phát hành có chữ ký và `lamp-update` arm64 cùng phiên bản đều phải hỗ trợ
`--robot`, các tệp đánh dấu bộ phận, cơ chế giữ nguyên cấu hình máy Pollen
và trình điều khiển rpicam. Không dùng bản chỉ dành cho Lamp.

- Kiểm tra `reachy-mini-daemon.service`, Python 3 có venv, systemd, ALSA,
  `flock`, `tar`, `zstd`, `/usr/bin/rpicam-vid` và dung lượng cho bản phát hành
  cùng các mô hình. Trình cài chỉ kiểm tra ngưỡng tối thiểu 2 GiB.
- Daemon của Pollen phải là `reachy-mini` 1.16.0, cùng phiên bản SDK của body.
  Nếu cũ hơn, hãy cập nhật Reachy qua Pollen trước. Nếu không, trình cài sẽ từ chối.
- Chuẩn bị thư mục tin cậy chứa `lamp-update`, `pai-bus` arm64 và `wheels/`.
  Trên máy Debian 13 arm64 tương ứng, từ thư mục gốc của kho mã, chạy
  `python3 -m pip wheel -w wheels reachy-mini==1.16.0 numpy scipy`.
  Lấy khóa công khai từ nguồn độc lập.
- Để dùng cử chỉ ghi sẵn, kể cả cái gật đầu của `pai hello`, lưu thư viện
  cảm xúc Pollen vào bộ nhớ đệm Hugging Face tại
  `/opt/pai/robots/reachy-mini/huggingface` cho tài khoản `pai` đọc. Phần thân
  đọc thư viện này khi không có mạng. Robot từng chạy ứng dụng của Pollen đã có
  sẵn thư viện trong `~/.cache/huggingface/hub/` của Pollen: chép thư mục
  dataset đó sang và giữ nguyên bản của Pollen. Thiếu thư viện thì mọi cử chỉ
  đều bị bỏ qua. Các tư thế cơ bản vẫn hoạt động.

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
`/var/lib/pai-setup/done`. Reachy đã có sẵn mạng và điểm phát Wi-Fi của Lamp
bị vô hiệu hóa, nên dùng thiết lập trên mạng sẵn có, `pai-setup online`, không
dùng trang điểm phát (xem bên dưới). Không tự tạo tệp báo hoàn tất. Sau đó
chạy `sudo systemctl start pai.target`: trình cài bật `pai-setup-done.path`
nhưng không khởi động nó, nên chỉ riêng tệp đánh dấu chưa khởi động gì cho
đến lần khởi động máy sau.

Reachy không có công tắc micrô. Dịch vụ `pai-reachy-privacy.service`
chạy `pai-controls` để phát trạng thái mà không đọc GPIO hay cảm ứng.
Voice và Ears cùng dùng chế độ `no-slide`. Voice cần bản tin `controls/state`
còn hiệu lực và sự cho phép của bộ điều khiển. Trạng thái tắt micrô được lưu
tại `/var/lib/pai/voice/mute/record.json`. Ears chỉ thu khi Voice còn cấp
quyền. Khi tắt micrô hoặc mất bản tin mới, cả hai ngừng thu. Chỉ xem trạng
thái dịch vụ chưa đủ để xác nhận micrô hoạt động.

Trước khi chạy, kiểm tra Pollen báo `available: true`, `released: false`
và `no_media: false`. Nếu ứng dụng khác như HAL đã mượn thiết bị, dịch vụ
bàn giao sẽ không khởi động. Hãy để ứng dụng đó trả thiết bị trước.
Không ép Pollen lấy lại thiết bị. Giữ các ứng dụng khác đóng trong lúc
bàn giao vì kiểm tra trạng thái và nhả thiết bị là hai yêu cầu riêng.

Kiểm tra lại trạng thái động cơ sau khi dừng bộ điều khiển cũ. HAL có
thể trả camera và âm thanh nhưng để động cơ ở trạng thái tắt. Dịch vụ
thân máy đang chạy chưa đủ để xác nhận chuyển động. Nếu chế độ khác
`enabled`, tạm dừng thử chuyển động cho đến khi người vận hành dọn
trống bàn và bật động cơ qua Pollen. Ghi lại và khôi phục chế độ trước
đó trước khi khởi động lại bộ điều khiển cũ.

Giọng nói và tai dùng bí danh ALSA riêng cho thẻ Audio. Camera và âm thanh
chờ Pollen xác nhận bàn giao. Để trả thiết bị, chạy
`sudo systemctl stop pai.target` và kiểm tra `released: false` bằng
`curl -fsS http://127.0.0.1:8000/api/media/status`. Nếu lỗi, xem
`journalctl -u pai-reachy-media`.

## Lần cài đầu tiên chạy được

Thứ Năm 17/12/2026, Reachy Mini Wireless ở văn phòng nhận bản có chữ ký 21827,
thiết lập trên mạng sẵn có và các bản sửa trong #11440. Sau đó `pai say` nói
và `pai hello` gật đầu từ máy tính. Các bước theo thứ tự:

1. **Dung lượng.** Trình cài cần trống 2 GiB. Robot từng chạy thế hệ đầu có
   thể thiếu. Chỉ xóa bộ nhớ đệm tạo lại được: bộ nhớ đệm uv của HAL cũ, bộ
   nhớ đệm uv và pip của root và pollen, cùng hai tệp chỉ mục gói của apt.
   Trước khi xóa, kiểm tra không có gì bên ngoài trỏ vào bộ nhớ đệm (venv của
   HAL cũ giữ tệp bằng liên kết cứng). Không xóa phần mềm, ứng dụng, mô hình
   hay bản ghi của Pollen.
2. **Cài** khi hệ cũ vẫn chạy:
   `sudo robots/reachy-mini/install.sh BUILD_DIR CHANNEL_URL KEY`. Trên robot
   từng chạy thế hệ đầu, sản phẩm tự mang khóa giọng nói và khóa Policy sang.
   Không ai chép khóa bằng tay.
3. **Dừng toàn bộ hệ cũ, không vô hiệu hóa.** Voice không khởi động khi
   `hal`, `os-server`, `led-boot` hoặc `led-shutdown` còn chạy ("explicit
   exclusive cutover required"):
   `sudo systemctl stop hal.service os-server.service`. Khi HAL dừng, Pollen
   báo `released: false` tại `/api/media/status`. Để trả robot lại, dừng
   `pai.target` rồi khởi động lại cả hai.
4. **Thiết lập không cần Wi-Fi.** `pai-setup online` (#11413) đọc một dòng yêu
   cầu. Để trống khóa thì giữ khóa trình cài đã mang sang. Tệp thiết lập là
   `os/crates/setup/fixtures/serve-own-page.json` trong mã nguồn, vì cài với
   `--setup off` không ghi tệp nào. Khi bản có chữ ký chưa có lệnh này, dùng
   bản dựng từ yêu cầu kéo đó.

   ```sh
   echo '{"timezone": "Asia/Ho_Chi_Minh"}' |
     sudo pai-setup online --config os/crates/setup/fixtures/serve-own-page.json --enable
   ```

5. **Khởi động:** `sudo systemctl start pai.target`. Voice, ears, eyes, body,
   name, bridge, media và privacy đều phải đang chạy.
6. **Động cơ.** HAL cũ để động cơ của Pollen ở trạng thái tắt, nên phần thân
   không cử động được. Kiểm tra `curl -fsS http://127.0.0.1:8000/api/motors/status`
   rồi, trong [giới hạn chuyển động](SAFETY.md), chạy
   `curl -X POST http://127.0.0.1:8000/api/motors/set_mode/enabled`.
7. **Cử chỉ.** Chép thư viện cảm xúc của Pollen vào bộ nhớ đệm của phần thân
   như trên, rồi chạy `sudo systemctl restart pai-body`.
8. **Từ máy tính**, ghi cùng một robot trong cả hai lệnh:

   ```sh
   pai hello <robot>
   pai say --robot <robot> "Hello, I am Reachy Mini, now on the new OS."
   ```

   Robot gật đầu rồi nói. Nếu không ghi tên, `pai` có thể chọn trình mô phỏng
   hoặc một robot khác đã lưu. Máy Mac có thể chặn Python của agent truy cập
   mạng nội bộ: chuyển tiếp cổng của bridge qua SSH
   (`ssh -N -L 8765:127.0.0.1:8765 <user>@<robot>`) và dùng `127.0.0.1:8765`
   làm `<robot>` trong cả hai lệnh.

Các bản sửa trong #11440, đo trên robot đó:

- **Bộ đệm loa và micrô.** Thẻ âm thanh chỉ chạy 16 kHz. Voice phát 24 kHz và
  chỉ nhận chu kỳ tối đa 10 ms, bộ đệm tối đa 40 ms. Loa giờ là `plug` bọc
  dmix, cả hai chiều dùng chu kỳ 160 và bộ đệm 640. Micrô thỉnh thoảng vẫn
  khựng 100–200 ms: khung bị bỏ và tiếp tục nghe.
- **CPU của Name.** Sản phẩm ghim `pai-name` vào lõi 6 và 7, mà Raspberry Pi 5
  bốn lõi không có (trạng thái 216/CPUAFFINITY). Một tệp drop-in bỏ ghim này.

Lưu ý khi khởi động lại: sau các bước này, hệ cũ và `pai.target` đều được bật.
Khi khởi động máy cả hai cùng chạy, và Voice không chạy cạnh HAL. Hãy dừng HAL
lần nữa, hoặc chọn hệ nào robot sẽ khởi động.

## Kiểm tra trong container

Trong container Debian 13 arm64 dùng một lần, không chạy systemd làm PID 1,
gắn kho mã chỉ đọc tại `/src`, cài `python3 systemd alsa-utils gcc libc6-dev`
rồi chạy `bash /src/robots/reachy-mini/reachy/test-container.sh`. Bài kiểm tra
ghi vào thư mục hệ thống trong container và mô phỏng kênh phát hành, cài SDK,
camera, dịch vụ Pollen và systemctl. Cần kiểm tra phần cứng riêng.
